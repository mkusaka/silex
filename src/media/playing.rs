//! Clock-based playback state and a visible-widget cache. Never persist track metadata.
use std::{
    sync::{Arc, Mutex},
    time::{SystemTime, UNIX_EPOCH},
};

pub fn now_s() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Playback {
    #[default]
    Stopped,
    Paused,
    Playing,
}

impl Playback {
    pub(super) fn parse(s: &str) -> Self {
        if ["playing", "fast forwarding", "rewinding"]
            .iter()
            .any(|p| s.eq_ignore_ascii_case(p))
        {
            Self::Playing
        } else if s.eq_ignore_ascii_case("paused") {
            Self::Paused
        } else {
            Self::Stopped
        }
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Artwork {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
}

#[derive(Clone, Default, PartialEq, Eq, Debug)]
pub struct NowPlaying {
    pub artwork: Option<Arc<Artwork>>,
    pub playback: Playback,
    pub app: String,
    pub bundle: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub pos_ms: i64,
    pub dur_ms: i64,
    pub synced_s: i64,
    pub fetched_s: i64,
    /// Opaque reference fixture field. Never open artwork paths from a player.
    pub art_path: String,
}

impl NowPlaying {
    pub fn demo(now_s: i64) -> Self {
        Self {
            playback: Playback::Playing,
            app: "Music".into(),
            bundle: "com.apple.Music".into(),
            title: "Midnight City".into(),
            artist: "M83".into(),
            album: "Hurry Up, We're Dreaming".into(),
            pos_ms: 102000,
            dur_ms: 243000,
            synced_s: now_s,
            fetched_s: now_s,
            ..Self::default()
        }
    }
    pub fn parse_tsv(raw: &str, now_s: i64) -> Self {
        for line in raw.lines().rev() {
            let Some(fields) = line.strip_prefix("NOW\t") else {
                continue;
            };
            let fields: Vec<_> = fields.split('\t').take(9).collect();
            if let [state, app, bundle, title, artist, album, pos, dur, art] = fields.as_slice() {
                return Self {
                    playback: Playback::parse(state),
                    app: (*app).into(),
                    bundle: (*bundle).into(),
                    title: (*title).into(),
                    artist: (*artist).into(),
                    album: (*album).into(),
                    pos_ms: pos.parse().unwrap_or(0),
                    dur_ms: dur.parse().unwrap_or(0),
                    synced_s: now_s,
                    fetched_s: now_s,
                    art_path: (*art).into(),
                    artwork: None,
                };
            }
        }
        Self::default()
    }
    pub fn is_active(&self) -> bool {
        self.playback != Playback::Stopped && !self.title.is_empty()
    }
    pub fn is_browser_tab(&self) -> bool {
        matches!(
            self.bundle.as_str(),
            "com.apple.Safari" | "com.brave.Browser" | "com.google.Chrome"
        )
    }
    pub fn is_playing_live(&self) -> bool {
        self.playback == Playback::Playing && self.dur_ms > 0
    }
    pub fn elapsed_s(&self, now: i64) -> i64 {
        let advance = if self.playback == Playback::Playing {
            now.saturating_sub(self.synced_s).max(0)
        } else {
            0
        };
        let position = (self.pos_ms / 1000).saturating_add(advance).max(0);
        if self.dur_ms >= 1000 {
            position.min(self.dur_ms / 1000)
        } else {
            position
        }
    }
    pub fn progress(&self, now: i64) -> f32 {
        let duration = self.dur_ms / 1000;
        if duration > 0 {
            self.elapsed_s(now) as f32 / duration as f32
        } else {
            -1.
        }
    }
    pub fn ends_at_s(&self) -> i64 {
        if self.is_playing_live() {
            self.synced_s
                .saturating_add(self.dur_ms.saturating_sub(self.pos_ms).max(0) / 1000)
        } else {
            0
        }
    }
    pub fn time_label(&self, now: i64) -> String {
        let clock = |s: i64| format!("{}:{:02}", s / 60, s % 60);
        let at = clock(self.elapsed_s(now));
        if self.dur_ms > 0 {
            format!("{at} / {}", clock(self.dur_ms / 1000))
        } else {
            at
        }
    }
    pub fn copy_text(&self) -> String {
        if self.title.is_empty() || self.artist.is_empty() {
            self.title.clone()
        } else {
            format!("{} — {}", self.title, self.artist)
        }
    }
}

#[derive(Default)]
struct Cache {
    frozen: bool,
    pending: bool,
    attempted: Option<i64>,
    track: Option<NowPlaying>,
}

impl Cache {
    fn begin(&mut self, now: i64) -> bool {
        if self.pending
            || self.frozen
            || self
                .attempted
                .is_some_and(|last| (0..30).contains(&now.saturating_sub(last)))
        {
            return false;
        }
        self.pending = true;
        self.attempted = Some(now);
        true
    }
    fn finish(&mut self, track: Option<NowPlaying>, now: i64) {
        self.pending = false;
        // Invalidation while a read is pending discards that pre-action result.
        if self.attempted.is_some() {
            self.attempted = Some(now);
            self.track = track.filter(NowPlaying::is_active);
        }
    }
}

#[derive(Default, Clone)]
pub struct NowPlayingCache(Arc<Mutex<Cache>>);

impl NowPlayingCache {
    /// A permanently offline fixture. Even an explicit refresh performs no I/O.
    pub fn from_snapshot(track: NowPlaying) -> Self {
        Self(Arc::new(Mutex::new(Cache {
            frozen: true,
            track: track.is_active().then_some(track),
            ..Cache::default()
        })))
    }
    pub fn current(&self) -> Option<NowPlaying> {
        self.0.lock().ok()?.track.clone()
    }
    pub fn is_frozen(&self) -> bool {
        self.0.lock().map_or(true, |cache| cache.frozen)
    }
    pub fn invalidate(&self) {
        if let Ok(mut cache) = self.0.lock()
            && !cache.frozen
        {
            cache.attempted = None;
            cache.track = None;
        }
    }
    /// Call only for a visible, enabled widget outside demo mode.
    pub fn refresh(&self) {
        if !self.0.lock().is_ok_and(|mut c| c.begin(now_s())) {
            return;
        }
        let state = self.0.clone();
        if std::thread::Builder::new()
            .name("media-snapshot".into())
            .spawn(move || {
                let track = super::snapshot().ok();
                if let Ok(mut cache) = state.lock() {
                    cache.finish(track, now_s());
                }
            })
            .is_err()
            && let Ok(mut cache) = self.0.lock()
        {
            cache.finish(None, now_s());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn last_complete_record_drives_the_clock_and_copy_text() {
        let raw = "NOW\tpaused\tOther\tb\tOld\t\t\t0\t0\t\r\nNOW\tplaying\tMusic\tb\tTrack\tArtist\tAlbum\t102000\t243000\tart.png\r\nNOW\tpaused\n";
        let track = NowPlaying::parse_tsv(raw, 500);
        assert!(track.is_active() && track.is_playing_live());
        assert_eq!(track.album, "Album");
        assert_eq!(track.art_path, "art.png");
        assert_eq!(track.copy_text(), "Track — Artist");
        assert_eq!(track.time_label(510), "1:52 / 4:03");
        assert_eq!(track.elapsed_s(499), 102);
        assert_eq!(track.elapsed_s(1000), 243);
        assert_eq!(track.ends_at_s(), 641);
        assert!((track.progress(500) - 0.4197).abs() < 0.001);
        assert_eq!(track.progress(i64::MAX), 1.);
        assert_eq!(
            NowPlaying::parse_tsv("unknown\nNOW\tplaying\tTrack", 1),
            NowPlaying::default()
        );
    }

    #[test]
    fn paused_unknown_and_extreme_times_are_bounded() {
        let mut track =
            NowPlaying::parse_tsv("NOW\tpaused\tApp\tb\tTrack\t\t\t30000\t258000\t\n", 900);
        assert!(track.is_active() && !track.is_playing_live());
        assert_eq!(track.time_label(1800), "0:30 / 4:18");
        assert_eq!(track.ends_at_s(), 0);
        assert_eq!(track.copy_text(), "Track");
        track = NowPlaying::parse_tsv("NOW\tplaying\tApp\tb\tTrack\tArtist\t\tabc\txyz\t", 1000);
        assert_eq!(track.progress(1000), -1.);
        assert_eq!(track.time_label(1000), "0:00");
        track.synced_s = i64::MIN;
        track.pos_ms = i64::MAX;
        assert_eq!(track.elapsed_s(i64::MAX), i64::MAX);
        track.synced_s = i64::MAX;
        track.pos_ms = i64::MIN;
        track.dur_ms = i64::MAX;
        assert_eq!(track.elapsed_s(1000), 0);
        assert_eq!(track.ends_at_s(), i64::MAX);
        track.title.clear();
        assert_eq!(track.copy_text(), "");
        assert!(!track.is_active());
    }

    #[test]
    fn frozen_widget_never_calls_the_provider() {
        let track = NowPlaying::demo(1000);
        assert_eq!(track.time_label(1000), "1:42 / 4:03");
        let cache = NowPlayingCache::from_snapshot(track.clone());
        cache.invalidate();
        cache.refresh();
        assert_eq!(cache.current(), Some(track));
        assert!(!cache.0.lock().unwrap().pending);
    }

    #[test]
    fn refresh_coalesces_requests_discards_stale_results_and_throttles_failures() {
        let cache = NowPlayingCache::default();
        {
            let mut inner = cache.0.lock().unwrap();
            assert!(inner.begin(100));
            assert!(!inner.begin(200));
        }
        cache.clone().invalidate();
        let mut inner = cache.0.lock().unwrap();
        inner.finish(Some(NowPlaying::demo(101)), 101);
        assert!(inner.track.is_none());
        assert!(inner.begin(102));
        inner.finish(None, 105);
        assert!(!inner.begin(134));
        assert!(inner.begin(135));
        inner.finish(Some(NowPlaying::demo(136)), 136);
        assert!(!inner.begin(165));
        assert!(inner.begin(166));
        inner.finish(Some(NowPlaying::default()), 167);
        assert!(inner.track.is_none());
        assert!(inner.begin(160));
    }
}
