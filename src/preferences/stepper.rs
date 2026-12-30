//! Horizontal settings shortcuts use the order of the public preset tables.
//! Keep the active row from the previous frame so arrow keys can be routed
//! before the search field consumes them as caret movement.
use super::{egui, sections::specs};
use serde_json::{Value, json};

#[derive(Default)]
pub(super) struct Stepper {
    selected: String,
    pending: Option<Value>,
}

fn cycles(key: &str, windows: bool) -> bool {
    match key {
        "appearance"
        | "accent"
        | "ui_scale"
        | "default_panel"
        | "glass.preset"
        | "window_gaps"
        | "clipboard.retention"
        | "clipboard.max_items"
        | "clipboard.max_bytes"
        | "clipboard.enter_action"
        | "labs.expand_motion" => true,
        "glass.backdrop" => windows,
        _ => false,
    }
}

fn next(key: &str, value: &Value, forward: bool) -> Option<Value> {
    let preset;
    let options = if key == "window_gaps" {
        preset = json!([0, 4, 8, 12, 16, 24]);
        preset.as_array()?
    } else {
        specs(key)?["allowed"].as_array()?
    };
    next_in(key, value, forward, options)
}

fn next_in(key: &str, value: &Value, forward: bool, options: &[Value]) -> Option<Value> {
    let n = options.len();
    if n == 0 {
        return None;
    }
    let pos = options.iter().position(|v| v == value);
    if key == "glass.preset" && pos.is_none() {
        return options.first().cloned();
    }
    let index = pos.unwrap_or(0);
    options
        .get((index + if forward { 1 } else { n - 1 }) % n)
        .cloned()
}

impl Stepper {
    pub(super) fn reset(&mut self) {
        self.selected.clear();
        self.pending = None;
    }
    pub(super) fn cancel(&mut self) -> bool {
        self.pending.take().is_some()
    }
    pub(super) fn input(&self, ui: &egui::Ui) -> Option<bool> {
        use egui::{Event, Key};
        if self.selected.is_empty()
            || ui
                .ctx()
                .data(|d| d.get_temp::<bool>(egui::Id::new("silex-ime-preedit")))
                .unwrap_or(false)
        {
            return None;
        }
        ui.input_mut(|input| {
            if input
                .events
                .iter()
                .any(|event| matches!(event, Event::Paste(_) | Event::Text(_) | Event::Ime(_)))
            {
                return None;
            }
            let mut step = None;
            input.events.retain(|event| {
                if let Event::Key {
                    key: key @ (Key::ArrowLeft | Key::ArrowRight),
                    pressed: true,
                    modifiers,
                    ..
                } = event
                    && modifiers.is_none()
                {
                    step = Some(*key == Key::ArrowRight);
                    return false;
                }
                true
            });
            step
        })
    }

    pub(super) fn select(&mut self, key: &str) -> bool {
        if key == self.selected {
            return true;
        }
        self.reset();
        if cycles(key, cfg!(windows)) {
            self.selected.push_str(key);
        }
        false
    }

    pub(super) fn step_saved(
        &mut self,
        current: &Value,
        forward: bool,
        app: &super::Launcher,
    ) -> Option<Value> {
        if self.selected != "glass.preset" || app.demo {
            return self.step(current, forward, app.demo);
        }
        let mut values = specs("glass.preset")?["allowed"].as_array()?.clone();
        for slot in 1..=6 {
            if silex::settings::glass::Fill::load(&app.home, slot).is_some() {
                values.push(json!(format!("custom{slot}")));
            }
        }
        next_in("glass.preset", current, forward, &values)
    }
    pub(super) fn step(&mut self, current: &Value, forward: bool, demo: bool) -> Option<Value> {
        let key = self.selected.as_str();
        let value = next(key, self.pending.as_ref().unwrap_or(current), forward)?;
        if !demo
            && matches!(
                key,
                "clipboard.retention" | "clipboard.max_items" | "clipboard.max_bytes"
            )
        {
            // A new cap can permanently prune history. Allow an explicit
            // confirmation before applying the proposed value.
            self.pending = (&value != current).then_some(value);
            None
        } else {
            Some(value)
        }
    }
    pub(super) fn confirm(&mut self) -> Option<Value> {
        self.pending.take()
    }
    pub(super) fn pending(&self) -> Option<&Value> {
        self.pending.as_ref()
    }
    pub(super) fn hint(&self) -> &'static str {
        if self.pending.is_some() {
            "May prune history   Save  Enter   Cancel  Esc"
        } else if !self.selected.is_empty() {
            "Change  ← →      Edit  Enter"
        } else {
            "Section  Tab      Choose  Enter"
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_follow_reference_order_wrap_and_skip_non_steppers() {
        for (key, cycle) in [
            ("accent", "sapphire monochrome copper teal"),
            ("appearance", "system dark light"),
            ("ui_scale", "small default large xlarge"),
            ("default_panel", "expanded compact"),
            ("glass.preset", "mist dusk obsidian carbon solid"),
            ("glass.backdrop", "auto mica acrylic tabbed none"),
            ("clipboard.enter_action", "paste copy"),
            ("clipboard.retention", "7d 30d 3m 1y forever"),
            ("clipboard.max_items", "500 2000 5000 unlimited"),
            ("clipboard.max_bytes", "512mb 2gb 5gb unlimited"),
            ("labs.expand_motion", "instant spring"),
        ] {
            assert!(cycles(key, true));
            let values: Vec<_> = cycle.split_whitespace().map(|s| json!(s)).collect();
            for (i, a) in values.iter().enumerate() {
                let b = &values[(i + 1) % values.len()];
                assert_eq!(next(key, a, true).as_ref(), Some(b), "{key}");
                assert_eq!(next(key, b, false).as_ref(), Some(a), "{key}");
            }
        }
        for pair in [0, 4, 8, 12, 16, 24, 0].windows(2) {
            assert_eq!(
                next("window_gaps", &json!(pair[0]), true),
                Some(json!(pair[1]))
            );
            assert_eq!(
                next("window_gaps", &json!(pair[1]), false),
                Some(json!(pair[0]))
            );
        }
        assert_eq!(next("window_gaps", &json!(7), false), Some(json!(24)));
        assert!(!cycles("glass.backdrop", false));
        assert!(!cycles("app_icon", true));
        assert!(!cycles("hyperkey.key", true));
    }

    #[test]
    fn saved_slots_wrap_in_numeric_order_and_demo_never_includes_them() {
        let root =
            std::env::temp_dir().join(format!("silex-step-slots-{}", getrandom::u64().unwrap()));
        std::fs::create_dir_all(root.join("config")).unwrap();
        let mut app = super::super::Launcher::new(root.clone(), true);
        let fill = silex::settings::glass::Fill {
            alpha: 222,
            tint: [4, 5, 6],
        };
        for slot in [2, 5] {
            fill.save(&root, slot).unwrap();
        }
        let mut stepper = Stepper::default();
        stepper.select("glass.preset");
        assert_eq!(
            stepper.step_saved(&json!("solid"), true, &app),
            Some(json!("mist"))
        );
        app.demo = false;
        for pair in ["solid", "custom2", "custom5", "mist"].windows(2) {
            assert_eq!(
                stepper.step_saved(&json!(pair[0]), true, &app),
                Some(json!(pair[1]))
            );
            assert_eq!(
                stepper.step_saved(&json!(pair[1]), false, &app),
                Some(json!(pair[0]))
            );
        }
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn live_limits_require_confirmation_and_moving_rows_discards_them() {
        let mut s = Stepper::default();
        s.select("clipboard.max_items");
        let current = json!("2000");
        assert_eq!(s.step(&current, false, false), None);
        assert_eq!(s.pending(), Some(&json!("500")));
        assert_eq!(s.step(&current, false, false), None);
        assert_eq!(s.pending(), Some(&json!("unlimited")));
        s.select("clipboard.max_bytes");
        assert!(s.pending().is_none());
        assert_eq!(s.step(&json!("512mb"), true, true), Some(json!("2gb")));
    }
}
