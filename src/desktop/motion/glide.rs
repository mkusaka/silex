//! Vertical displacement of a pinned result relative to its current layout slot.
pub(super) struct Glide {
    start: f64,
    from: f32,
    target: f32,
}

impl Glide {
    pub(super) fn at(y: f32) -> Self {
        Self {
            start: 0.,
            from: y,
            target: y,
        }
    }

    /// Return the paint offset and whether another frame is needed.
    pub(super) fn place(
        &mut self,
        now: f64,
        last_painted: f32,
        slot: f32,
        drag: Option<f32>,
        reduced: bool,
    ) -> (f32, bool) {
        if let Some(delta) = drag {
            // Direct manipulation follows the pointer even with reduced motion.
            // Dropping exactly on the target must discard any interrupted glide.
            *self = Self::at(slot + delta);
            return (delta, false);
        }
        if reduced {
            *self = Self::at(slot);
            return (0., false);
        }
        if self.target != slot {
            self.from = last_painted;
            self.start = now;
            self.target = slot;
        }
        let distance = self.from - slot;
        if distance == 0. {
            return (0., false);
        }
        let f = factor(now - self.start, distance.abs());
        if f == 0. {
            *self = Self::at(slot);
        }
        ((distance * f * 2.).round() / 2., f > 0.)
    }
}

// Reference Spring.smooth: 240 ms, zero bounce. Solve the critically
// damped step from rest at the frame timestamp, independent of refresh rate.
pub(super) fn factor(elapsed: f64, distance: f32) -> f32 {
    let t = elapsed.max(0.) as f32;
    let omega = std::f32::consts::TAU / 0.24;
    let phase = omega * t;
    let decay = (-phase).exp();
    let f = (1. + phase) * decay;
    let speed = distance * omega * phase * decay;
    if t > 0.8 || (f * distance < 0.25 && speed < 8.) {
        0.
    } else {
        f
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn critically_damped_reorder_lands_on_the_half_point_grid() {
        for distance in [80., -80.] {
            let mut glide = Glide::at(distance);
            let mut y = distance;
            for frame in 0..=38 {
                let (offset, moving) = glide.place(frame as f64 / 120., y, 0., None, false);
                assert!(offset.abs() <= y.abs() && offset * distance >= 0.);
                assert_eq!((offset * 2.).fract(), 0.);
                assert_eq!(moving, frame < 37);
                match frame {
                    0 => assert_eq!(offset, distance),
                    6 => assert_eq!(offset.abs(), 50.),
                    12 => assert_eq!(offset.abs(), 21.),
                    24 => assert_eq!(offset.abs(), 2.5),
                    _ => {}
                }
                y = offset;
            }
            assert_eq!(y, 0.);
        }
    }

    #[test]
    fn interrupted_reflow_turns_from_the_last_painted_position() {
        let mut glide = Glide::at(0.);
        glide.place(0., 0., 80., None, false);
        let (offset, _) = glide.place(0.1, 0., 80., None, false);
        let painted = 80. + offset;
        assert_eq!(glide.place(0.1, painted, 0., None, false), (painted, true));
        assert_eq!(glide.place(1., painted, 0., None, false), (0., false));
    }

    #[test]
    fn reduced_motion_snaps_and_does_not_resume_an_old_glide() {
        let mut glide = Glide::at(10.);
        assert_eq!(glide.place(0., 10., 50., None, false), (-40., true));
        assert_eq!(glide.place(0.01, 10., 50., None, true), (0., false));
        assert_eq!(glide.place(0.02, 50., 50., None, false), (0., false));
        assert_eq!(glide.place(0.03, 50., 50., Some(11.), true), (11., false));
        assert_eq!(glide.place(0.04, 61., 90., None, true), (0., false));
    }

    #[test]
    fn exact_drop_does_not_replay_the_pre_drag_offset() {
        let mut glide = Glide::at(0.);
        glide.place(0., 0., 40., None, false);
        assert_eq!(glide.place(0.01, 0., 40., Some(40.), false), (40., false));
        assert_eq!(glide.place(0.02, 80., 80., None, false), (0., false));
    }
}
