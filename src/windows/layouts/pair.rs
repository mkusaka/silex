//! A summon records the application owner. Resolve its window number only
//! when both the switcher and the independent layout scan find one window.
use super::{Layouts, Preview, Rect, Result, STALE, close};
use serde_json::Value;

#[derive(Clone, Debug)]
struct Target {
    pid: u32,
    wid: u32,
    bundle: String,
    frame: Rect,
}

impl Target {
    fn parse(row: &Value) -> Option<Self> {
        let pair = &row["pair"];
        let id = |v: &Value| {
            let n = v.as_u64()?;
            (1..=i32::MAX as u64).contains(&n).then_some(n as u32)
        };
        let bundle = pair["bundle"].as_str()?;
        if bundle.is_empty()
            || bundle.len() > 512
            || bundle.contains(char::is_control)
            || row["minimized"] == true
        {
            return None;
        }
        Some(Self {
            pid: id(&row["pid"])?,
            wid: id(&pair["wid"])?,
            bundle: bundle.to_owned(),
            frame: Rect::checked(serde_json::from_value(pair["frame"].clone()).ok()?).ok()?,
        })
    }
}

/// Opaque, in-memory identities from the Switch Window inventory.
#[derive(Clone, Debug)]
pub struct PairRequest {
    left: Target,
    right: Target,
}
impl PairRequest {
    pub(crate) fn resolve<'a>(
        rows: impl Iterator<Item = &'a Value>,
        selected: &Value,
        pid: u32,
        bundle: &str,
    ) -> Option<Self> {
        let mut candidates = rows.filter(|row| row["pid"] == pid);
        let origin = candidates.next()?;
        if candidates.next().is_some() || origin["pair"]["only"] != true {
            return None;
        }
        let left = Target::parse(origin)?;
        let right = Target::parse(selected)?;
        if left.bundle != bundle || left.pid == right.pid || left.wid == right.wid {
            return None;
        }
        Some(Self { left, right })
    }
}

impl Layouts {
    /// Only produce a review. Execution repeats the normal transaction checks.
    pub fn pair_with_current(&self, request: &PairRequest, gap: i64) -> Result<Preview> {
        let snap = &self.snapshot;
        let resolve = |target: &Target| {
            let mut candidates = snap.windows.iter().enumerate().filter(|(_, window)| {
                window.pid == target.pid
                    && window.wid == target.wid
                    && window.bundle == target.bundle
                    && snap.eligible(window)
                    && close(window.frame, target.frame, 1)
            });
            let (index, _) = candidates.next()?;
            candidates.next().is_none().then_some(index)
        };
        if snap
            .windows
            .iter()
            .filter(|w| w.pid == request.left.pid)
            .count()
            != 1
        {
            return Err(STALE.into());
        }
        self.pair(
            resolve(&request.left).ok_or(STALE)?,
            resolve(&request.right).ok_or(STALE)?,
            gap,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::browser;

    #[test]
    fn pair_requires_the_summoned_pid_bundle_and_two_distinct_window_receipts() {
        let rows = browser::snapshot("windows", true).unwrap();
        let request = |selected: usize, pid, bundle: &str| {
            browser::window_pair(&rows, &rows[selected], pid, bundle)
        };
        for index in [0, 3, 4] {
            assert!(request(index, 2001, "com.apple.Terminal").is_none());
        }
        assert!(request(1, 2001, "com.apple.Safari").is_none());
        assert!(request(1, 99, "com.apple.Terminal").is_none());
        let separate = browser::snapshot("windows", true).unwrap();
        assert!(browser::window_pair(&rows, &separate[1], 2001, "com.apple.Terminal").is_none());
        let pair = request(1, 2001, "com.apple.Terminal").unwrap();
        let mut layouts = Layouts::demo();
        let plan = layouts.pair_with_current(&pair, 12).unwrap();
        assert_eq!(plan.changes[0].source.wid, 102);
        assert_eq!(plan.changes[1].source.wid, 101);
        assert_eq!(plan.changes[1].target.x, 12);
        assert!(!layouts.can_restore());
        layouts.execute(&plan).unwrap();
        assert!(layouts.can_restore());
        assert!(layouts.pair_with_current(&pair, 12).is_err());
    }

    #[test]
    fn a_later_owner_window_or_mutated_identity_invalidates_the_proposal() {
        let rows = browser::snapshot("windows", true).unwrap();
        let pair = browser::window_pair(&rows, &rows[2], 2001, "com.apple.Terminal").unwrap();
        for case in 0..6 {
            let mut state = Layouts::demo();
            let rows = &mut state.snapshot.windows;
            match case {
                0 => rows[2].pid += 1,
                1 => rows[2].wid += 10,
                2 => rows[2].bundle = "com.example.Notes".into(),
                3 => rows[0].frame.y += 2,
                4 => rows[0].flags &= !8,
                _ => {
                    let mut duplicate = rows[0].clone();
                    duplicate.wid += 42;
                    rows.push(duplicate);
                }
            }
            assert!(state.pair_with_current(&pair, 0).is_err());
            assert!(!state.can_restore());
        }
    }
}
