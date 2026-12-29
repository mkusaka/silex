//! The storage_scan audit fixture from Switchblade v0.1.3 motion_scenarios.blood.
//! The live scanner never consumes these snapshots.
use super::{Value, json, scan_spring};

const NAMES: [&str; 7] = [
    "Library", "Movies", "Music", "Work", "Code", "Photos", "Games",
];
// Each batch contributes measured bytes, in discovery order, and a visited count.
const BATCHES: [(u32, [u64; 7], u64); 5] = [
    (5, [900, 600, 250, 50, 0, 0, 0], 12),
    (29, [0, 0, 0, 0, 700, 500, 300], 84),
    (53, [0, 0, 0, 2050, 0, 0, 0], 291),
    (75, [1700, 0, 0, 0, 0, 0, 0], 465),
    (87, [0, 0, 0, 0, 2400, 0, 0], 1001),
];
const FINAL: f32 = 9450.;
// For a promotion, the old slot closes while another opens. The largest
// current slot owns both the painted label and the hit rectangle.
const SLOTS: [(usize, u32, u32); 10] = [
    (4, 87, 0),
    (0, 75, 0),
    (3, 53, 0),
    (0, 5, 75),
    (4, 29, 87),
    (1, 5, 0),
    (5, 29, 0),
    (6, 29, 0),
    (2, 5, 0),
    (3, 5, 53),
];
#[derive(Copy, Clone, Default)]
pub(super) struct Pose {
    pub top: f32,
    pub height: f32,
}
impl Pose {
    pub(super) fn alpha(self) -> f32 {
        let f = (self.height * 2. - 1.).clamp(0., 1.);
        f * f * (3. - 2. * f)
    }
}
pub(super) struct Frame {
    pub report: Value,
    pub rows: [Pose; 7],
}
fn time(first: f64, tick: u32) -> f64 {
    first + f64::from(tick - 5) / 120.
}
fn sectors(first: f64, now: f64) -> [f32; 7] {
    let mut arcs = [0.; 7];
    for (tick, add, _) in BATCHES {
        let growth = scan_spring(Some(time(first, tick)), now, 0.42);
        for (arc, delta) in arcs.iter_mut().zip(add) {
            *arc += delta as f32 * growth;
        }
    }
    arcs
}
pub(super) fn progress(first: f64, now: f64) -> f32 {
    (sectors(first, now).iter().sum::<f32>() / FINAL).clamp(0., 1.)
}
pub(super) fn frame(first: f64, now: f64) -> Frame {
    let mut amounts = [0_u64; 7];
    let mut visited = 0;
    for (tick, add, count) in BATCHES {
        if now + 1e-9 < time(first, tick) {
            break;
        }
        for (amount, delta) in amounts.iter_mut().zip(add) {
            *amount += delta;
        }
        visited = count;
    }
    let phase = |tick| scan_spring(Some(time(first, tick)), now, 0.52);
    let mut rows = [Pose::default(); 7];
    let mut top = 0.;
    for (i, open, close) in SLOTS {
        let opened = if open == 5 { 1. } else { phase(open) };
        let closed = if close == 0 { 0. } else { phase(close) };
        let height = (opened - closed).clamp(0., 1.);
        if height >= rows[i].height {
            rows[i] = Pose { top, height };
        }
        top += height;
    }
    let arcs = sectors(first, now);
    let total = amounts.iter().sum::<u64>();
    let items = NAMES
        .into_iter()
        .enumerate()
        .filter(|(i, _)| amounts[*i] > 0)
        .map(|(i, name)| json!({"name":name,"bytes":amounts[i],"sector":arcs[i]/FINAL}))
        .collect::<Vec<_>>();
    let done = total == FINAL as u64;
    let report = json!({"bytes":total,"visited":visited,"rows":items,"partial":done,"skipped":if done{3}else{0},"scanning":!done});
    Frame { report, rows }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn interrupted_rank_handoffs_obey_visible_row_limits() {
        let first = 5. / 120.;
        let mut last = [(0_f32, 0_f32); 7];
        let mut last_growth = 0.;
        let mut peak_step = 0_f32;
        let mut peak_alpha = 0_f32;
        for n in 0..=213 {
            let now = f64::from(n) / 120.;
            let sample = frame(first, now);
            let growth = progress(first, now);
            assert!((last_growth..=1.).contains(&growth));
            last_growth = growth;
            let expected = match n {
                0..5 => 0,
                5..29 => 1800,
                29..53 => 3300,
                53..75 => 5350,
                75..87 => 7050,
                _ => 9450,
            };
            assert_eq!(sample.report["bytes"], expected);
            let items = sample.report["rows"].as_array().unwrap();
            let arc = items
                .iter()
                .map(|v| v["sector"].as_f64().unwrap())
                .sum::<f64>();
            assert!((arc - f64::from(growth)).abs() < 1e-6);
            let mut bounds = Vec::new();
            for (i, pose) in sample.rows.into_iter().enumerate() {
                let alpha = pose.alpha() * scan_spring(Some(first), now, 0.32);
                let center = (pose.top + pose.height / 2.) * 33.;
                peak_alpha = peak_alpha.max((alpha - last[i].1).abs());
                if alpha > 0.05 && last[i].1 > 0.05 {
                    peak_step = peak_step.max((center - last[i].0).abs());
                }
                if alpha > 0.15 {
                    for &(start, end) in &bounds {
                        assert!(pose.top + pose.height <= start + 1e-5 || pose.top >= end - 1e-5);
                    }
                    bounds.push((pose.top, pose.top + pose.height));
                }
                last[i] = (center, alpha);
            }
        }
        assert_eq!(last_growth, 1.);
        assert!((0.5..=6.).contains(&peak_step));
        assert!((0.01..=0.15).contains(&peak_alpha));
        let end = frame(first, 2.);
        assert_eq!(end.rows[4].top, 0.);
        assert_eq!(end.rows[0].top, 1.);
        assert_eq!(end.rows[3].top, 2.);
    }
}
