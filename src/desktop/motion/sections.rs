//! Section headings and the raised edge of a dropped pin use the same
//! critically damped response as the row displacement.
use super::glide::{Glide, factor};

#[derive(Default)]
pub(super) struct Fade {
    visible: Option<bool>,
    from: f32,
    alpha: f32,
    start: f64,
}

impl Fade {
    pub(super) fn sample(&mut self, visible: bool, now: f64, reduced: bool) -> f32 {
        let goal = if visible { 1. } else { 0. };
        let previous = self.visible.replace(visible);
        if reduced || previous.is_none() {
            self.from = goal;
        } else if previous != Some(visible) {
            self.from = self.alpha;
            self.start = now;
        }
        let f = if self.from == goal {
            0.
        } else {
            factor(now - self.start, 24.)
        };
        self.alpha = goal + (self.from - goal) * f;
        self.alpha
    }
}

#[derive(Default)]
pub(super) struct Section {
    fade: Fade,
    y: Option<f32>,
    glide: Option<Glide>,
}

impl Section {
    /// A missing heading fades at its last position. A new one fades in at
    /// rest. An existing heading carries its position across pin changes.
    pub(super) fn sample(
        &mut self,
        target: Option<f32>,
        now: f64,
        reduced: bool,
    ) -> Option<(f32, f32, bool)> {
        let alpha = self.fade.sample(target.is_some(), now, reduced);
        let Some(y) = target else {
            self.glide = None;
            return self.y.filter(|_| alpha > 0.).map(|y| (y, alpha, true));
        };
        let glide = self.glide.get_or_insert_with(|| Glide::at(y));
        let (offset, moving) = glide.place(now, self.y.unwrap_or(y), y, None, reduced);
        self.y = Some(y + offset);
        Some((y + offset, alpha, moving || alpha < 1.))
    }
}

#[derive(Default)]
pub(super) struct Lift {
    held: bool,
    dropped: Option<f64>,
}

impl Lift {
    pub(super) fn sample(&mut self, held: bool, now: f64, reduced: bool) -> f32 {
        if std::mem::replace(&mut self.held, held) && !held {
            self.dropped = Some(now);
        }
        if held || reduced {
            self.dropped = None;
        }
        if held {
            1.
        } else {
            self.dropped.map_or(0., |start| factor(now - start, 24.))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_and_last_pin_fade_at_rest_and_reverse_without_a_flash() {
        let mut section = Section::default();
        assert_eq!(section.sample(None, 0., false), None);
        assert_eq!(section.sample(Some(12.), 1., false), Some((12., 0., true)));
        let partial = section.sample(Some(12.), 1.05, false).unwrap();
        assert!(partial.1 > 0. && partial.1 < 1.);
        assert_eq!(section.sample(None, 1.05, false), Some(partial));
        assert_eq!(section.sample(None, 1.5, false), None);
    }

    #[test]
    fn suggestions_follow_displaced_rows_and_snap_on_reduced_motion() {
        let mut section = Section::default();
        assert_eq!(section.sample(Some(0.), 0., false), Some((0., 1., false)));
        assert_eq!(section.sample(Some(80.), 1., false), Some((0., 1., true)));
        assert_eq!(section.sample(Some(80.), 1.1, false), Some((59., 1., true)));
        assert_eq!(section.sample(Some(80.), 1.2, true), Some((80., 1., false)));
        assert_eq!(section.sample(None, 1.3, true), None);
    }

    #[test]
    fn exact_drop_still_settles_the_raised_edge() {
        let mut lift = Lift::default();
        assert_eq!(lift.sample(false, 0., false), 0.);
        assert_eq!(lift.sample(true, 1., false), 1.);
        assert_eq!(lift.sample(false, 1.1, false), 1.);
        assert!((0.05..0.95).contains(&lift.sample(false, 1.2, false)));
        assert_eq!(lift.sample(false, 1.5, false), 0.);
        assert_eq!(lift.sample(true, 2., true), 1.);
        assert_eq!(lift.sample(false, 2.1, true), 0.);
    }
}
