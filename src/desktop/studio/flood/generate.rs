//! Build the entire effect from one seeded stream, in emission order.
//! Shape hashes use particle indices and never advance the motion stream.
use super::{Particle, flight};

const DROP: u32 = 0;
const POOL: u32 = 1;
const STREAK: u32 = 2;
const HARD_END: u32 = 8;
const DRAIN: u32 = 16;
const DRIP: u32 = 32;
const LIMIT: usize = 4096;

fn mix(mut x: u64) -> u64 {
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

struct Stream(u64);

impl Stream {
    fn unit(&mut self) -> f32 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        ((mix(self.0) >> 11) as f64 / (1u64 << 53) as f64) as f32
    }
    fn range(&mut self, low: f32, high: f32) -> f32 {
        low + (high - low) * self.unit()
    }
    fn stay(&mut self, end: f32, at: f32) -> f32 {
        (end - at - self.range(0., 0.5)).max(0.3)
    }
}

struct Stage {
    out: Vec<Particle>,
    seed: u64,
    w: f32,
    h: f32,
    k: f32,
    z: f32,
    end: f32,
}

fn base(x0: f32, y0: f32, radius_pt: f32, delay_s: f32, life_s: f32) -> Particle {
    Particle {
        x0,
        y0,
        radius_pt,
        delay_s,
        life_s,
        vx: 0.,
        vy: 0.,
        span_s: 0.012,
        shape: 0.,
        amp: 1.,
        film: 1.,
        kind_seed: 0,
    }
}

impl Stage {
    fn push(&mut self, flags: u32, mut p: Particle) {
        p.life_s = p.life_s.min(self.end - p.delay_s);
        if self.out.len() >= LIMIT || p.life_s < 0.05 {
            return;
        }
        let hash = mix(self.seed ^ (self.out.len() as u64 + 1)) >> 40;
        p.kind_seed = ((hash as u32) << 8) | flags;
        self.out.push(p);
    }
    fn drip(&mut self, rng: &mut Stream, x: f32, y: f32, len: f32, r: f32, at: f32) {
        let span_s = rng.range(1.1, 1.9) * (0.7 + len / (420. * self.k));
        let life = rng.stay(self.end, at);
        self.push(
            STREAK | DRIP,
            Particle {
                vx: rng.range(-0.02, 0.02) * len,
                vy: len,
                span_s,
                shape: rng.range(0.34, 0.5),
                ..base(x, y, r, at, life)
            },
        );
    }
    fn still(&mut self, rng: &mut Stream) {
        for i in 0..14 {
            let x = (i as f32 + rng.range(0.15, 0.85)) * self.w / 14.;
            let long = rng.unit();
            let len = self.h * (0.05 + 0.3 * long * long);
            let vx = rng.range(-0.02, 0.02) * len;
            let r = rng.range(4.5, 8.) * self.k;
            self.push(
                STREAK | DRIP,
                Particle {
                    vx,
                    vy: len,
                    span_s: 1.,
                    shape: rng.range(0.34, 0.5),
                    ..base(x, -6. * self.k, r, 0., self.end)
                },
            );
        }
    }

    fn wash(&mut self, rng: &mut Stream, at: f32) {
        let k = self.k;
        let cols = (self.w / (30. * k)) as usize;
        let center = rng.range(0.3, 0.7);
        for i in 0..cols {
            if self.out.len() == LIMIT {
                return;
            }
            let x = (i as f32 + rng.unit()) * self.w / cols as f32;
            let start = at + (x / self.w - center).abs() * 0.55 + rng.range(0., 0.12);
            let r = rng.range(28., 40.) * k;
            let life = at + rng.range(2.65, 2.85) - start;
            self.push(
                STREAK,
                Particle {
                    vy: self.h + 160. * k,
                    span_s: rng.range(0.8, 1.05),
                    shape: 1.,
                    amp: 0.,
                    ..base(x, -60. * k, r, start + 0.05, life)
                },
            );
            for _ in 0..2 {
                let fat = rng.unit();
                let r = (5. + 27. * fat * fat * fat) * k;
                let rx = x + rng.range(-15., 15.) * k;
                let begins = start + rng.range(0., 0.1);
                let lean = rng.range(-28., 28.) * k;
                let fall = self.h + r * 6.;
                let duration = rng.range(0.55, 1.);
                let life = rng.range(2.4, 3.4);
                self.push(
                    STREAK | DRAIN,
                    Particle {
                        vx: lean,
                        vy: fall,
                        span_s: duration,
                        shape: rng.range(0.15, 0.45),
                        ..base(rx, -r * 2., r, begins, life)
                    },
                );
                for _ in 0..6 {
                    let s = rng.range(0.25, 0.95);
                    let hx = rx + lean * s * s;
                    let hy = -r * 2. + fall * s * s;
                    let fling = 2. * fall * s / duration;
                    self.push(
                        DROP,
                        Particle {
                            vx: rng.range(-420., 420.) * self.z,
                            vy: fling * rng.range(0.2, 0.9),
                            span_s: 0.014,
                            film: 0.,
                            ..base(
                                hx,
                                hy,
                                (1.3 + 3.2 * rng.unit()) * k,
                                begins + s * duration,
                                rng.range(0.5, 1.2),
                            )
                        },
                    );
                }
            }
        }
    }

    #[allow(clippy::approx_constant)] // Preserve the source's rounded launch angle.
    fn spray(&mut self, rng: &mut Stream, x: f32, start: f32) {
        let y = self.h + 6.;
        for i in 0..70 {
            let fraction = (i as f32 + rng.unit()) / 70.;
            let at = start + fraction * 0.2;
            let speed = rng.range(500., 1700.) * self.z;
            let angle = -1.5708 + rng.range(-0.8, 0.8) * rng.unit();
            let size = rng.unit();
            let r = (1.6 + (6. - 1.6) * size * size) * self.k;
            let vx = angle.cos() * speed;
            let vy = angle.sin() * speed;
            if rng.unit() >= 0.25 {
                let life = 1.6 * rng.range(0.8, 1.);
                self.push(
                    DROP,
                    Particle {
                        vx,
                        vy,
                        film: 0.,
                        span_s: rng.range(0.008, 0.016),
                        ..base(x, y, r, at, life)
                    },
                );
                continue;
            }
            let air = rng.range(0.18, 0.95);
            let (hx, hy, hvx, hvy) = flight(x, y, vx, vy, air, self.h);
            self.push(
                DROP | HARD_END,
                Particle {
                    vx,
                    vy,
                    film: 0.,
                    ..base(x, y, r, at, air)
                },
            );
            if hx > 0. && hx < self.w && hy > 0. && hy < self.h {
                let speed = (hvx * hvx + hvy * hvy).sqrt().max(1.);
                let long = rng.range(0.15, 0.9);
                let pool = r * rng.range(1.5, 2.6);
                let landed = at + air;
                let life = rng.stay(self.end, landed);
                self.push(
                    POOL,
                    Particle {
                        vx: hvx / speed * long,
                        vy: hvy / speed * long,
                        span_s: 0.05,
                        shape: rng.range(1., 5.),
                        ..base(hx, hy, pool, landed, life)
                    },
                );
                if rng.unit() < 0.3 {
                    let len = rng.range(20., 150.) * self.k;
                    let delay = landed + rng.range(0.1, 0.7);
                    self.drip(
                        rng,
                        hx,
                        hy + pool * 0.4,
                        len,
                        (pool * 0.38).clamp(1.6, 4.5),
                        delay,
                    );
                }
            }
        }
    }
    fn flood(&mut self, rng: &mut Stream) {
        let (w, h, k) = (self.w, self.h, self.k);
        let mut at = 0.;
        for wave in [1, 2, 5] {
            for _ in 0..wave {
                let x = w * if wave == 1 {
                    rng.range(0.42, 0.58)
                } else {
                    rng.range(0.06, 0.94)
                };
                let len = h * rng.range(0.2, 0.42);
                let r = rng.range(6., 9.5) * k;
                let start = at + rng.range(0., 0.12);
                self.drip(rng, x, -6. * k, len, r, start);
            }
            at += 0.36;
        }
        let pour = at + 0.05;
        self.wash(rng, pour);
        for i in 0..7 {
            let x = (i as f32 + rng.range(0.1, 0.9)) * w / 7.;
            let lands = pour + rng.range(0.72, 1.15);
            self.spray(rng, x, lands);
        }
        for _ in 0..28 {
            let x = w * rng.range(0.03, 0.97);
            let y = h * rng.range(0.05, 0.9);
            let r = rng.range(5., 15.) * k;
            let at = pour + rng.range(0.8, 1.4);
            let life = rng.stay(self.end, at);
            self.push(
                POOL,
                Particle {
                    vy: 0.5,
                    span_s: 0.3,
                    shape: rng.range(3., 9.),
                    ..base(x, y, r, at, life)
                },
            );
            if rng.unit() < 0.6 {
                let len = rng.range(40., 260.) * k;
                let starts = at + rng.range(0.6, 1.4);
                self.drip(
                    rng,
                    x,
                    y + r * 0.5,
                    len,
                    (r * 0.4).clamp(2.2 * k, 5. * k),
                    starts,
                );
            }
        }
    }
}

pub(super) fn particles(seed: u64, w: f32, h: f32, reduced: bool) -> Vec<Particle> {
    let z = h / 920.;
    let mut sg = Stage {
        out: Vec::with_capacity(if reduced { 14 } else { LIMIT }),
        seed,
        w,
        h,
        k: z.clamp(0.75, 1.7),
        z,
        end: if reduced { 1.4 } else { 5.2 },
    };
    let mut rng = Stream(seed);
    if reduced {
        sg.still(&mut rng)
    } else {
        sg.flood(&mut rng)
    }
    sg.out
}

#[cfg(test)]
mod tests {
    use super::*;
    const SEED: u64 = 0x5357_424c_434e_4654;

    #[test]
    fn demo_stream_and_shape_hash_are_independent() {
        let mut stream = Stream(SEED);
        // First five SplitMix64 units for the reference demo seed, rounded to f32.
        assert_eq!(
            std::array::from_fn::<_, 5, _>(|_| stream.unit().to_bits()),
            [
                0x3ed4_97dc,
                0x3f5b_5783,
                0x3f7b_41d4,
                0x3f57_3f74,
                0x3e8b_c60c,
            ]
        );
        for reduced in [false, true] {
            assert_eq!(
                particles(SEED, 1200., 920., reduced)[0].kind_seed,
                0x58f6_8422
            );
        }
    }

    #[test]
    fn reduced_mode_only_uses_fourteen_hanging_drips() {
        let list = particles(SEED, 1400., 920., true);
        assert_eq!(list.len(), 14);
        for (i, p) in list.iter().enumerate() {
            assert_eq!(p.kind_seed & 255, STREAK | DRIP);
            assert_eq!((p.delay_s, p.life_s, p.y0), (0., 1.4, -6.));
            assert!((15.0..=85.).contains(&(p.x0 - 100. * i as f32)));
        }
    }

    #[test]
    fn wash_emits_one_sheet_two_ropes_and_twelve_drops_per_column() {
        let list = particles(SEED, 1200., 920., false);
        assert!(list[..8].iter().all(|p| p.kind_seed & 255 == STREAK | DRIP));
        for col in list[8..608].as_chunks::<15>().0 {
            assert_eq!((col[0].kind_seed & 255, col[0].amp), (STREAK, 0.));
            for rope in col[1..].as_chunks::<7>().0 {
                assert_eq!(rope[0].kind_seed & 255, STREAK | DRAIN);
                assert!(rope[1..].iter().all(|p| p.kind_seed & 255 == DROP));
            }
        }
        assert_eq!(
            list[608..]
                .iter()
                .filter(|p| p.kind_seed & 7 == DROP)
                .count(),
            490
        );
        assert!(
            list.iter()
                .all(|p| p.life_s >= 0.05 && p.delay_s + p.life_s <= 5.20001)
        );
        assert_eq!(particles(SEED, 16_384., 920., false).len(), LIMIT);
    }
}
