//! A shared phase keeps the seconds, minutes and hours in sync at rollover.
use super::*;
use egui::{Align2, FontId, Pos2, Rect, vec2};

#[derive(Default, Clone, Copy)]
pub(super) struct Wheel {
    source: Option<(u64, i64)>,
    left: i64,
    at: f64,
    start: Option<f64>,
}
impl Wheel {
    fn phase(&mut self, row: &Value, now: f64, snap: bool) -> f32 {
        let source = row["id"].as_u64().zip(row["ends_s"].as_i64());
        let left = row["left_s"].as_i64().unwrap_or_default();
        if snap || row["state"] != "running" || source.is_none() || now <= 0. {
            *self = Self::default();
            return 0.;
        }
        let changed = self.left != left;
        if self.source != source
            || !(0.0..=1.5).contains(&(now - self.at))
            || (changed && (left + 1 != self.left || matches!(self.left, 3600 | 36000)))
        {
            self.start = None;
        } else if changed {
            self.start = Some(now);
        }
        self.source = source;
        self.at = now;
        self.left = left;
        if let Some(start) = self.start {
            let elapsed = (now - start) as f32;
            if elapsed < 0.32 {
                // Critically damped return, with a one-cell initial displacement.
                let x = elapsed * (10. / 0.32);
                return (1. + x) * (-x).exp();
            }
            self.start = None;
        }
        0.
    }
    pub(super) fn paint(
        &mut self,
        ui: &egui::Ui,
        row: &Value,
        origin: Pos2,
        scale: f32,
        ink: Color32,
        snap: bool,
    ) -> f32 {
        let t = ui.input(|i| i.time);
        let phase = self.phase(row, t, snap || ui.style().animation_time <= 0.);
        let clock = row["clock"].as_str().unwrap_or_default();
        let old = if phase > 0. {
            ui.ctx().request_repaint();
            timers::clock(self.left + 1)
        } else {
            String::new()
        };
        let font = FontId::proportional(44. * scale);
        let mut x = origin.x;
        for (idx, c) in clock.bytes().enumerate() {
            let w = if c == b':' { 11. } else { 26. } * scale;
            let center = egui::pos2(x + w / 2., origin.y);
            let h = 52. * scale;
            let p = ui
                .painter()
                .with_clip_rect(Rect::from_center_size(center, vec2(w, h)));
            let digit = |b: u8, d: f32| {
                p.text(
                    center + vec2(0., d * h),
                    Align2::CENTER_CENTER,
                    char::from(b),
                    font.clone(),
                    ink,
                )
            };
            if let Some(&prev) = old.as_bytes().get(idx)
                && prev != c
            {
                digit(prev, 1. - phase);
                digit(c, -phase);
            } else {
                digit(c, 0.);
            }
            x += w;
        }
        x - origin.x
    }
}
#[test]
fn wheel_only_rolls_one_second_for_the_same_deadline() {
    let mut w = Wheel::default();
    let mut row = serde_json::json!({"state":"running","id":8,"left_s":60,"ends_s":99});
    assert_eq!(w.phase(&row, 1., false), 0.);
    row["left_s"] = 59.into();
    assert_eq!(w.phase(&row, 2., false), 1.);
    let mut last = 1.;
    for frame in 1..=40 {
        let phase = w.phase(&row, 2. + f64::from(frame) / 120., false);
        assert!(phase >= 0. && phase < last || phase == 0.);
        last = phase;
    }
    assert_eq!(last, 0.);
    for (before, after, delay) in [
        (36000, 35999, 1.),
        (3600, 3599, 1.),
        (61, 59, 1.),
        (8, 7, 2.),
    ] {
        row["left_s"] = before.into();
        w.phase(&row, 3., false);
        row["left_s"] = after.into();
        assert_eq!(w.phase(&row, 3. + delay, false), 0.);
    }
    row["left_s"] = 6.into();
    row["id"] = 7.into();
    assert_eq!(w.phase(&row, 6., false), 0.);
    row["left_s"] = 5.into();
    assert_eq!(w.phase(&row, 7., true), 0.);
}
