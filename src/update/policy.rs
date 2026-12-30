//! Pure scheduling decisions. The host provides verified records, activity and a monotonic clock.
use super::manifest::Release;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Off,
    Idle,
    Checking,
    Current,
    Available,
    Downloading,
    Ready,
    Installing,
    Failed,
}

impl Phase {
    fn busy(self) -> bool {
        matches!(self, Self::Checking | Self::Downloading | Self::Installing)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Wait,
    Check,
    Stage,
    Install,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Activity {
    pub visible: bool,
    pub preventing_sleep: bool,
    pub idle_seconds: u64,
}

#[derive(Debug)]
pub struct Policy {
    phase: Phase,
    automatic: bool,
    dev: bool,
    next: i64,
    since: i64,
    failures: u32,
    sequence: u64,
    cohort: u8,
    etag: String,
    offered: Option<Release>,
    staged: Option<String>,
    refused: Option<String>,
}

impl Policy {
    pub fn new(
        now: i64,
        channel: &str,
        eligible: bool,
        automatic: bool,
        sequence: u64,
        cohort: u8,
    ) -> Self {
        let enabled = eligible && matches!(channel, "stable" | "dev") && cohort < 100;
        Self {
            phase: if enabled { Phase::Idle } else { Phase::Off },
            automatic,
            dev: channel == "dev",
            next: now.saturating_add(10),
            since: now,
            failures: 0,
            sequence,
            cohort,
            etag: String::new(),
            offered: None,
            staged: None,
            refused: None,
        }
    }
    pub fn phase(&self) -> Phase {
        self.phase
    }
    pub fn next_check(&self) -> i64 {
        self.next
    }
    pub fn etag(&self) -> &str {
        &self.etag
    }
    pub fn candidate(&self) -> Option<&Release> {
        self.offered.as_ref()
    }
    fn begin(&mut self, now: i64, phase: Phase, action: Action) -> Action {
        self.since = now;
        self.phase = phase;
        action
    }

    pub fn tick(&mut self, now: i64, user_requested: bool, activity: Activity) -> Action {
        if self.phase == Phase::Off {
            return Action::Wait;
        }
        if self.phase.busy() {
            if now.saturating_sub(self.since) >= 360 {
                self.failed(now, false);
            }
            return Action::Wait;
        }
        if self.phase == Phase::Ready
            && self.automatic
            && !activity.visible
            && !activity.preventing_sleep
            && activity.idle_seconds >= 300
        {
            return self.install(now);
        }
        if user_requested || now >= self.next {
            return self.begin(now, Phase::Checking, Action::Check);
        }
        Action::Wait
    }

    pub fn failed(&mut self, now: i64, verification: bool) {
        if !self.phase.busy() {
            return;
        }
        if verification && matches!(self.phase, Phase::Downloading | Phase::Installing) {
            self.refused = self.offered.as_ref().map(|r| r.sha256.clone());
            self.staged = None;
        }
        self.next = now.saturating_add((300i64 << self.failures.min(4)).min(3600));
        self.failures = self.failures.saturating_add(1);
        self.phase = if self.staged.is_some() {
            Phase::Ready
        } else {
            Phase::Failed
        };
    }

    /// Only the host can authenticate a manifest. Never supply an unverified record here.
    pub fn manifest(&mut self, now: i64, release: Release, etag: &str) -> Action {
        if self.phase != Phase::Checking {
            return Action::Wait;
        }
        if etag.len() > 256
            || etag.chars().any(char::is_control)
            || self.offered.as_ref().is_some_and(|r| {
                release.sequence < r.sequence
                    || (release.sequence == r.sequence && r.sha256 != release.sha256)
            })
        {
            self.failed(now, false);
            return Action::Wait;
        }
        if self
            .offered
            .as_ref()
            .is_none_or(|r| r.sha256 != release.sha256)
        {
            self.staged = None;
            self.refused = None;
        }
        self.offered = Some(release);
        self.etag = etag.into();
        self.decide(now)
    }

    pub fn unchanged(&mut self, now: i64) -> Action {
        if self.phase != Phase::Checking {
            return Action::Wait;
        }
        if self.etag.is_empty() || self.offered.is_none() {
            self.failed(now, false);
            return Action::Wait;
        }
        self.decide(now)
    }

    fn decide(&mut self, now: i64) -> Action {
        let Some(r) = &self.offered else {
            return Action::Wait;
        };
        self.failures = 0;
        self.next = now.saturating_add(if self.dev { 600 } else { 3600 });
        self.phase = if r.sequence <= self.sequence || (!r.required && self.cohort >= r.rollout) {
            self.staged = None;
            Phase::Current
        } else if self.refused.as_ref() == Some(&r.sha256) {
            Phase::Failed
        } else if self.staged.as_ref() == Some(&r.sha256) {
            Phase::Ready
        } else {
            Phase::Available
        };
        if self.automatic {
            self.stage(now)
        } else {
            Action::Wait
        }
    }

    pub fn stage(&mut self, now: i64) -> Action {
        if self.phase != Phase::Available {
            return Action::Wait;
        }
        self.begin(now, Phase::Downloading, Action::Stage)
    }

    pub fn verified(&mut self, now: i64, digest: &str) {
        if self.phase != Phase::Downloading {
            return;
        }
        if self.offered.as_ref().is_none_or(|r| r.sha256 != digest) {
            self.failed(now, true);
            return;
        }
        self.staged = Some(digest.into());
        self.phase = Phase::Ready;
    }

    pub fn install(&mut self, now: i64) -> Action {
        if self.phase != Phase::Ready {
            return Action::Wait;
        }
        self.begin(now, Phase::Installing, Action::Install)
    }

    pub fn installed(&mut self, now: i64) {
        if self.phase == Phase::Installing
            && let Some(r) = &self.offered
        {
            self.sequence = r.sequence;
            self.staged = None;
            self.decide(now);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn candidate() -> Release {
        Release {
            version: "1.2.3".into(),
            sequence: 2,
            sha256: "ab".repeat(32),
            size: 11,
            url: "artifact".into(),
            rollout: 35,
            required: false,
        }
    }
    fn check(p: &mut Policy, now: i64) {
        assert_eq!(p.tick(now, true, Activity::default()), Action::Check);
    }

    #[test]
    fn disabled_and_timeout_retry_intervals() {
        for (channel, eligible, bucket) in
            [("local", true, 0), ("dev", false, 0), ("stable", true, 100)]
        {
            let mut p = Policy::new(0, channel, eligible, true, 0, bucket);
            assert_eq!(p.tick(20, true, Activity::default()), Action::Wait);
            assert_eq!(p.phase(), Phase::Off);
        }
        let mut p = Policy::new(0, "dev", true, true, 0, 0);
        let mut now = 10;
        for seconds in [300, 600, 1200, 2400, 3600, 3600] {
            assert_eq!(p.tick(now - 1, false, Activity::default()), Action::Wait);
            assert_eq!(p.tick(now, false, Activity::default()), Action::Check);
            p.tick(now + 359, true, Activity::default());
            assert_eq!(p.phase(), Phase::Checking);
            now += 360;
            p.tick(now, false, Activity::default());
            assert_eq!(p.phase(), Phase::Failed);
            now += seconds;
            assert_eq!(p.next_check(), now);
        }
    }

    #[test]
    fn rollout_required_and_replay() {
        for cohort in 0..100 {
            for required in [false, true] {
                for installed in [1, 2, 3] {
                    let mut p = Policy::new(0, "stable", true, false, installed, cohort);
                    check(&mut p, 1);
                    let mut r = candidate();
                    r.required = required;
                    assert_eq!(p.manifest(2, r, "v1"), Action::Wait);
                    assert_eq!(
                        p.phase() == Phase::Available,
                        installed < 2 && (required || cohort < 35)
                    );
                    assert_eq!(p.next_check(), 3602);
                    assert_eq!(p.install(3), Action::Wait);
                }
            }
        }
    }

    #[test]
    fn not_modified_and_verification_refusal() {
        let mut p = Policy::new(0, "dev", true, true, 0, 0);
        check(&mut p, 0);
        p.unchanged(1);
        assert_eq!(p.phase(), Phase::Failed);
        check(&mut p, 2);
        assert_eq!(p.manifest(3, candidate(), "v2"), Action::Stage);
        assert_eq!(p.next_check(), 603);
        p.failed(4, false);
        check(&mut p, 5);
        assert_eq!(p.unchanged(6), Action::Stage);
        p.verified(7, "mismatched");
        check(&mut p, 8);
        assert_eq!(p.unchanged(9), Action::Wait);
        assert_eq!(p.phase(), Phase::Failed);
        let mut r = candidate();
        r.sha256 = "cd".repeat(32);
        check(&mut p, 10);
        assert_eq!(p.manifest(11, r.clone(), "alternate"), Action::Wait);
        assert_eq!(p.etag(), "v2");
        check(&mut p, 12);
        r.sequence += 1;
        assert_eq!(p.manifest(13, r, "v3"), Action::Stage);
    }

    #[test]
    fn automatic_requires_verified_hidden_idle_panel() {
        let mut p = Policy::new(0, "dev", true, true, 0, 0);
        check(&mut p, 0);
        let r = candidate();
        p.manifest(1, r.clone(), "v2");
        p.verified(2, &r.sha256);
        for (visible, preventing_sleep, idle_seconds) in
            [(true, false, 300), (false, true, 500), (false, false, 299)]
        {
            assert_eq!(
                p.tick(
                    3,
                    false,
                    Activity {
                        visible,
                        preventing_sleep,
                        idle_seconds
                    }
                ),
                Action::Wait
            );
        }
        assert_eq!(
            p.tick(
                4,
                false,
                Activity {
                    idle_seconds: 300,
                    ..Default::default()
                }
            ),
            Action::Install
        );
        p.installed(5);
        assert_eq!(p.phase(), Phase::Current);
        check(&mut p, 6);
        assert_eq!(p.unchanged(7), Action::Wait);
        assert_eq!(p.phase(), Phase::Current);
    }
}
