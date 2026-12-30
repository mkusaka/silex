//! The animation observes committed changes. It never consumes a queue entry
//! or dispatches a paste, and retains no clipboard text or pixels.
use super::{Deck, Kind, Launcher, egui};
use egui::{Color32, Rect, vec2};

#[derive(Clone, Copy)]
struct Card {
    id: usize,
    rect: Rect,
    dx: f32,
}

#[derive(Default)]
pub(super) struct Motion {
    front: Option<Card>,
    exit: Option<(Card, bool, Option<f64>)>,
    spring: Option<(f64, f32)>,
}

pub(super) fn reduced(ui: &egui::Ui, app: &Launcher) -> bool {
    ui.style().animation_time <= 0.
        || app
            .options
            .get("_reduced_motion")
            .and_then(|value| value.as_bool())
            == Some(true)
}

pub(super) fn layer(front: Rect, depth: usize) -> Rect {
    let depth = depth.min(6) as f32;
    let size = front.size() * (1. - 0.04 * depth);
    Rect::from_center_size(
        front.center_bottom() + vec2(0., 10. * depth - size.y / 2.),
        size,
    )
}

fn flight(from: f32, right: bool, seconds: f64) -> Option<(egui::Vec2, f32)> {
    if !(0.0..0.16).contains(&seconds) {
        return None;
    }
    let t = (seconds / 0.16) as f32;
    let ease = 1. - (1. - t).powi(3);
    let target = if right { 440. } else { -440. };
    let half = |x: f32| (x * 2.).round() / 2.;
    Some((
        vec2(half(from + (target - from) * ease), half(-10. * ease)),
        1. - t * t,
    ))
}

impl Motion {
    pub(super) fn track(&mut self, id: usize, rect: Rect, dx: f32) {
        self.front = Some(Card { id, rect, dx });
    }
    pub(super) fn committed(&mut self, id: usize) {
        self.exit = self
            .front
            .take()
            .filter(|slot| slot.id == id)
            .map(|slot| (slot, true, None));
        self.spring = None;
    }
    pub(super) fn dropping(&mut self) {
        if let Some((_, right, _)) = &mut self.exit {
            *right = false;
        }
    }
    pub(super) fn snap_back(&mut self, now: f64, dx: f32) {
        self.spring = Some((now, dx));
    }
    pub(super) fn offset(&mut self, ui: &egui::Ui, drag: Option<f32>, reduced: bool) -> f32 {
        if reduced || drag.is_some() {
            self.spring = None;
            return drag.unwrap_or_default();
        }
        let Some((start, dx)) = self.spring else {
            return 0.;
        };
        let dt = ui.input(|i| i.time) - start;
        if !(0.0..0.25).contains(&dt) {
            self.spring = None;
            return 0.;
        }
        ui.ctx().request_repaint();
        let phase = (dt * std::f64::consts::TAU / 0.25) as f32;
        let decay = 0.85;
        let b = (1_f32 - decay * decay).sqrt();
        dx * (-decay * phase).exp() * ((b * phase).cos() + decay / b * (b * phase).sin())
    }
}

impl Deck {
    pub(super) fn paint_exit(&mut self, ui: &egui::Ui, app: &Launcher) {
        if reduced(ui, app) || self.stack.together || self.stack.menu.is_some() {
            self.stack.motion.exit = None;
            return;
        }
        let Some((card, right, start)) = &mut self.stack.motion.exit else {
            return;
        };
        let now = ui.input(|i| i.time);
        let Some((offset, alpha)) = flight(card.dx, *right, now - *start.get_or_insert(now)) else {
            self.stack.motion.exit = None;
            return;
        };
        let Some(item) = self.history.items.get(card.id) else {
            self.stack.motion.exit = None;
            return;
        };
        let r = card.rect.translate(offset);
        let mut p = ui.painter_at(r);
        p.set_opacity(alpha);
        p.rect_filled(
            r,
            12.,
            if *right {
                Color32::from_rgb(32, 70, 62)
            } else {
                Color32::from_rgb(83, 40, 45)
            },
        );
        let inside = r.shrink(12.);
        let label = if item.kind == Kind::Image {
            format!("Image · {} × {}", item.width, item.height)
        } else {
            item.text.chars().take(512).collect()
        };
        let galley = p.layout(
            label,
            egui::FontId::monospace(14.),
            Color32::WHITE,
            inside.width().max(1.),
        );
        p.with_clip_rect(inside.intersect(p.clip_rect())).galley(
            inside.min,
            galley,
            Color32::WHITE,
        );
        ui.ctx().request_repaint();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pointer_drag_releases_once_and_a_cancelled_drag_springs_back() {
        let ctx = egui::Context::default();
        let app = Launcher::new(Default::default(), true);
        let mut deck = Deck::default();
        deck.open_queue(&app);
        let draw = |deck: &mut Deck, time, events| {
            let raw = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(750., 460.))),
                time: Some(time),
                focused: true,
                events,
                ..Default::default()
            };
            let output = ctx.run(raw, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| deck.deck(ui, &app));
            });
            assert!(output.platform_output.commands.is_empty());
        };
        let button = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        draw(&mut deck, 0., vec![]);
        for (t, distance, len) in [(1., 45., 4), (2., -88., 3), (3., 94., 2)] {
            let start = deck.stack.motion.front.unwrap().rect.center();
            let end = start + vec2(distance, 0.);
            draw(
                &mut deck,
                t,
                vec![egui::Event::PointerMoved(start), button(start, true)],
            );
            draw(&mut deck, t + 0.02, vec![egui::Event::PointerMoved(end)]);
            draw(&mut deck, t + 0.04, vec![button(end, false)]);
            assert_eq!(deck.queue.len(), len);
            assert_eq!(deck.stack.motion.spring.is_some(), len == 4);
            assert_eq!(deck.stack.motion.exit.is_some(), len != 4);
            draw(&mut deck, t + 0.35, vec![]);
            assert!(deck.stack.motion.spring.is_none() && deck.stack.motion.exit.is_none());
            assert_eq!(deck.queue.len(), len);
        }
        assert_eq!(deck.queue, [5, 7]);
    }

    #[test]
    fn reduced_motion_snaps_without_consuming_more_cards() {
        let ctx = egui::Context::default();
        for reduced in [false, true] {
            let mut app = Launcher::new(Default::default(), true);
            app.options.insert("_reduced_motion".into(), reduced.into());
            let mut deck = Deck::default();
            deck.open_queue(&app);
            deck.stack.motion.track(0, Rect::ZERO, -72.);
            deck.execute_stack(&ctx, &app, super::super::Command::Drop);
            for _ in 0..2 {
                let output = ctx.run(Default::default(), |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        deck.paint_exit(ui, &app);
                    });
                });
                assert!(output.platform_output.commands.is_empty());
                assert_eq!(deck.stack.motion.exit.is_none(), reduced);
                assert_eq!(deck.queue, [1, 5, 7]);
            }
        }
    }
    #[test]
    fn seven_cards_have_ten_point_lips_and_a_four_percent_step() {
        let r = Rect::from_min_size(egui::pos2(195., 114.), vec2(360., 190.));
        for n in 0..=6 {
            let layer = layer(r, n);
            assert!((layer.width() - 360. * (1. - 0.04 * n as f32)).abs() < 0.001);
            assert_eq!(layer.center().x, 375.);
            assert_eq!(layer.bottom(), 304. + 10. * n as f32);
        }
    }
    #[test]
    fn exit_requires_matching_receipt_and_ends_after_160ms() {
        let mut m = Motion::default();
        m.track(2, Rect::ZERO, 72.);
        m.committed(1);
        assert!(m.exit.is_none());
        m.track(2, Rect::ZERO, 72.);
        m.committed(2);
        assert!(m.exit.is_some());
        assert_eq!(flight(72., true, 0.), Some((vec2(72., 0.), 1.)));
        assert_eq!(flight(-72., false, 0.08), Some((vec2(-394., -9.), 0.75)));
        assert_eq!(flight(0., true, 0.16), None);
    }
}
